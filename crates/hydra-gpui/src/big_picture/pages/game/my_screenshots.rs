//! The game page sidebar's My Screenshots box: the user's four newest
//! uploads of the game in a two-column grid, or the community's top four
//! when the user has none, the loading / empty message with the hotkey
//! hint, and View all.
//!
//! Reads only: `GET /users/{me}/screenshots?take=4&sort=recent&shop&objectId`
//! and `GET /games/{shop}/{objectId}/screenshots?take=4&sort=top`.
//!
//! The pending local screenshots (through the main app's local screenshot
//! service) merge with the uploads (recent first) as local tiles; a failed
//! upload read beside them shows the partial notice and its Retry.
//!
//! A local tile's Y (or its pill) asks for a confirmation; Delete goes
//! through the main app's local screenshot service.
//!
//! A on any tile opens the lightbox on the box's entries (local and
//! uploaded): a local one with the local screenshot sidebar
//! (`local_sidebar.rs`).
//!
//! The local list and the uploads read on their own; the box settles when
//! the uploads answer or 1.5s after it mounted with the local list read;
//! the local list follows the service live (a capture, an upload's state,
//! a delete).

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::api::Options;
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::{Page, Screenshot};

use super::super::screenshots;
use crate::app::tr;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::{css_shadow, exact, icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::theme::{black, white};

pub const REGION_ID: &str = "game-my-screenshots";
pub const GRID_REGION_ID: &str = "game-my-screenshots-grid";
pub const VIEW_ALL_ID: &str = "game-my-screenshots-view-all";
/// Screenshots the box shows.
const COUNT: usize = 4;
const OWNER_FEED_RETRY_DELAY: Duration = Duration::from_millis(1500);

/// The focus id of a box item.
fn item_id(id: &str) -> String {
    format!("game-my-screenshot-{id}")
}

/// The partial notice's Retry.
pub const RETRY_ID: &str = "game-my-screenshots-retry";

/// What the box has loaded.
#[derive(Default)]
pub struct MyScreenshots {
    /// The user's uploads of the game (`Err` when the first page failed).
    pub mine: Option<Result<Page, ()>>,
    /// The community's top screenshots, asked for when the user has none.
    pub community: Option<Page>,
    /// This game's local screenshots not uploaded yet, newest first (None
    /// until read).
    pub local: Option<Vec<LocalScreenshot>>,
    pub observed_uploads: HashMap<String, Option<String>>,
    /// The uploads feed's next page: loading, and a failed page.
    pub more_loading: bool,
    /// When the game's box mounted (the 1.5s wait starts).
    pub since: Option<std::time::Instant>,
    pub more_failed: bool,
    pub mine_revision: u64,
}

impl MyScreenshots {
    /// A write elsewhere (a like): the box's copies follow.
    pub fn apply_edit(&mut self, id: &str, edit: &hydra_core::screenshots::feed::Edit) {
        let mine = self.mine.as_mut().and_then(|r| r.as_mut().ok());
        for page in mine.into_iter().chain(self.community.as_mut()) {
            for s in page.items.iter_mut().filter(|s| s.id == id) {
                edit.apply(s);
            }
        }
    }

    /// A delete elsewhere (the lightbox's): the box drops it.
    pub fn remove(&mut self, id: &str) {
        let mine = self.mine.as_mut().and_then(|r| r.as_mut().ok());
        for page in mine.into_iter().chain(self.community.as_mut()) {
            page.items.retain(|s| s.id != id);
        }
    }
}

/// The lightbox's paging source for the box's uploads feed.
pub const MINE_PAGING: &str = "game-my-screenshots";

/// The lightbox's entries: every merged item, a local one only while no
/// older upload is still to load.
pub fn viewer_entries(state: &MyScreenshots) -> Vec<screenshots::lightbox::Entry> {
    let mine_items: &[Screenshot] = match &state.mine {
        Some(Ok(page)) => &page.items,
        _ => &[],
    };
    let local_items: &[LocalScreenshot] = state.local.as_deref().unwrap_or(&[]);
    let has_more_uploaded = matches!(&state.mine, Some(Ok(p)) if p.next_cursor.is_some());
    let oldest_upload = mine_items.last().map(|s| s.captured_at);
    merged(local_items, mine_items)
        .into_iter()
        .filter(|e| match e {
            Entry::Local(l) => {
                !has_more_uploaded || oldest_upload.is_none_or(|t| l.captured_at >= t)
            }
            Entry::Uploaded(_) => true,
        })
        .map(|e| match e {
            Entry::Local(l) => screenshots::lightbox::Entry::Local(l.clone()),
            Entry::Uploaded(s) => screenshots::lightbox::Entry::Uploaded(s.clone()),
        })
        .collect()
}

/// The game's pending local screenshots, through the main app's local
/// screenshot service: on a worker.
pub fn fetch_local(shop: &str, object_id: &str) -> Vec<LocalScreenshot> {
    // a page opened at startup (`--big-picture` on a game) can ask before
    // the screenshot service is up (it starts deferred): wait for it a
    // little
    for _ in 0..60 {
        if crate::screenshots::service().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let all = if crate::screenshot_ui::mock_enabled() {
        crate::screenshot_ui::mock_local::for_game(shop, object_id)
    } else {
        crate::screenshots::local_screenshots_for_game(shop, object_id)
    };
    hydra_core::screenshots::mine::pending_for_game(&all, shop, object_id)
}

pub fn replace_local(
    current: &mut Option<Vec<LocalScreenshot>>,
    observed_uploads: &mut HashMap<String, Option<String>>,
    screenshots: &[LocalScreenshot],
    shop: &str,
    object_id: &str,
) -> (bool, bool) {
    let previous = current.as_deref().unwrap_or_default();
    let mut next = hydra_core::screenshots::mine::pending_for_game(screenshots, shop, object_id);
    let mut refresh = false;
    if shop != "custom" {
        let pending_count = next.len();
        for shot in screenshots
            .iter()
            .filter(|s| s.matches_game(shop, object_id) && s.is_published())
        {
            let visible = previous.iter().any(|s| s.client_id == shot.client_id);
            let observed = observed_uploads.get(&shot.client_id);
            if (visible || observed.is_some()) && observed != Some(&shot.moderation_status) {
                observed_uploads.insert(shot.client_id.clone(), shot.moderation_status.clone());
                refresh = true;
            }
            if visible {
                next.push(shot.clone());
            }
        }
        if next.len() > pending_count {
            next.sort_by(|a, b| b.captured_at.cmp(&a.captured_at));
        }
    }
    if current.as_ref() == Some(&next) {
        return (false, false);
    }
    *current = Some(next);
    (true, refresh)
}

pub fn awaiting_uploads(local: &Option<Vec<LocalScreenshot>>) -> Vec<String> {
    local
        .iter()
        .flatten()
        .filter(|s| s.is_published() && s.moderation_status.as_deref() != Some("BLOCKED"))
        .filter_map(|s| s.screenshot_id.clone())
        .collect()
}

pub fn read_owner_feed(
    mut fetch: impl FnMut() -> Option<Result<Page, ()>>,
    awaiting: &[String],
) -> Option<Result<Page, ()>> {
    let result = fetch();
    let should_retry = !awaiting.is_empty()
        && match &result {
            Some(Ok(page)) => awaiting
                .iter()
                .any(|id| !page.items.iter().any(|s| &s.id == id)),
            Some(Err(())) => true,
            None => false,
        };
    if should_retry {
        std::thread::sleep(OWNER_FEED_RETRY_DELAY);
        if let Some(Ok(page)) = fetch() {
            return Some(Ok(page));
        }
    }
    result
}

pub fn settle_local_uploads(local: &mut Option<Vec<LocalScreenshot>>) {
    if let Some(shots) = local {
        shots.retain(LocalScreenshot::is_pending);
    }
}

/// One of My Screenshots' entries.
#[derive(Clone, Copy)]
pub enum Entry<'a> {
    Local(&'a LocalScreenshot),
    Uploaded(&'a Screenshot),
}

impl Entry<'_> {
    pub fn captured_at(&self) -> i64 {
        match self {
            Entry::Local(s) => s.captured_at,
            Entry::Uploaded(s) => s.captured_at,
        }
    }
}

/// The local and uploaded screenshots merged, newest first, a local one
/// before an upload taken at the same moment.
pub fn merged<'a>(local: &'a [LocalScreenshot], uploaded: &'a [Screenshot]) -> Vec<Entry<'a>> {
    let local_times: Vec<i64> = local.iter().map(|s| s.captured_at).collect();
    let uploaded_times: Vec<i64> = uploaded.iter().map(|s| s.captured_at).collect();
    hydra_core::screenshots::mine::merge(&local_times, &uploaded_times, "recent")
        .into_iter()
        .map(|item| match item {
            hydra_core::screenshots::mine::MineItem::Local(i) => Entry::Local(&local[i]),
            hydra_core::screenshots::mine::MineItem::Uploaded(i) => Entry::Uploaded(&uploaded[i]),
        })
        .filter(|item| match item {
            Entry::Local(s) => {
                !s.is_published()
                    || !uploaded
                        .iter()
                        .any(|shot| Some(shot.id.as_str()) == s.screenshot_id.as_deref())
            }
            Entry::Uploaded(_) => true,
        })
        .collect()
}

/// A local tile's two looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TileVariant {
    /// the sidebar's thumbnails: 10px corners, the outline 3px out
    Thumbnail,
    /// View all's cards: 12px corners, the outline 4px out
    Card,
}

/// The screenshot's upload is in flight.
fn upload_in_flight(s: &LocalScreenshot) -> bool {
    matches!(s.state.as_str(), "queued" | "uploading")
        || (s.state == "uploaded" && s.moderation_status.as_deref() != Some("BLOCKED"))
}

/// A local tile: the local file (its preview when it has one) cropped to
/// 16:9 on black, the image icon when it can't be read, and the Y / Delete
/// pill at the bottom right, shown on hover or focus (0.15s ease). Y or a
/// press on the pill asks the delete confirmation unless deleting is off
/// (a delete or an upload running: the pill at 0.5); A opens the viewer
/// (`on_open`: the lightbox's local slot).
pub fn local_tile(
    s: &LocalScreenshot,
    focus_id: String,
    width: f32,
    variant: TileVariant,
    overrides: FocusOverrides,
    focus_after: Option<String>,
    on_open: Option<Handler>,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let height = width * 9. / 16.;
    let (dw, dh) = (
        (width * scale).round().max(1.) as u32,
        (height * scale).round().max(1.) as u32,
    );
    let path = s.preview_path.clone().unwrap_or_else(|| s.path.clone());
    let art = crate::big_picture::pages::library::art::picture(
        &format!("bp-local-screenshot:{dw}x{dh}:{path}"),
        &path,
        move |image| {
            crate::big_picture::pages::library::art::Made::from(
                crate::big_picture::pages::library::art::cover_fill(&image, dw, dh),
            )
        },
    );
    let (radius, offset) = match variant {
        TileVariant::Thumbnail => (10., 3.),
        TileVariant::Card => (12., 4.),
    };
    let failed = art.is_failed();
    let image = art.image().map(|image| {
        gpui::img(gpui::ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .rounded(px(radius))
            .object_fit(gpui::ObjectFit::Fill)
    });
    let placeholder = failed.then(|| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon("image", 24., theme::text_secondary()))
    });
    let lit = nav::is_focused(&focus_id);
    let hover_key = format!("{focus_id}-hover");
    let hovered = nav::pointer_events() && crate::big_picture::components::fx::hovered(&hover_key);
    // the actions: opacity 0 -> 1, 0.15s ease
    let shown = crate::big_picture::components::fx::level(
        &format!("{focus_id}-actions"),
        lit || hovered,
        150.,
        crate::theme::ease,
        window,
    );
    let busy = LOCAL_DELETE.with(|d| d.borrow().busy.contains(&s.client_id));
    let can_delete = !busy && s.state != "uploaded" && !upload_in_flight(s);
    // the delete confirmation, with where the focus goes after
    let remove = {
        let shot = s.clone();
        Handler::new(move |_, cx| {
            if can_delete {
                request_local_delete(&shot, focus_after.clone(), cx);
            }
        })
    };
    let action = div()
        .id(SharedString::from(format!("{focus_id}-delete")))
        .on_click({
            let remove = remove.clone();
            move |_, window, cx| {
                cx.stop_propagation();
                (remove.0)(window, cx)
            }
        })
        .flex()
        .items_center()
        .gap(px(4.))
        .h(px(24.))
        .pl(px(3.))
        .pr(px(theme::spacing(1.5)))
        .border_1()
        .border_color(white(0.15))
        .rounded(px(999.))
        .bg(black(0.55))
        .backdrop_blur(px(10.))
        .text_color(white(0.95))
        .when(!can_delete, |d| d.opacity(0.5))
        .child(
            // the button hint
            div()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(18.))
                .h(px(18.))
                .px(px(3.))
                .rounded(px(999.))
                .bg(white(0.9))
                .text_color(black(1.))
                .text_size(px(10.))
                .line_height(theme::normal_line_height(10.))
                .font_weight(FontWeight::BOLD)
                .child(tr("big_picture.screenshots_gamepad_button_y")),
        )
        .child(icon("trash-bold", 14., white(0.95)));
    let actions = div()
        .absolute()
        .right(px(theme::spacing(1.5)))
        .bottom(px(theme::spacing(1.5)))
        .flex()
        .gap(px(theme::SPACING_UNIT))
        .opacity(shown)
        .grayscale_text()
        .child(action);
    let body = div()
        .id(SharedString::from(focus_id.clone()))
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .overflow_hidden()
                .bg(black(1.))
                .children(image)
                .children(placeholder)
                .child(actions),
        )
        // hovered / focused: 2px white, 3px (4px on a card) out
        .when(lit || hovered, |d| {
            d.child(outline(2., offset, radius, white(1.)))
        });
    let body = crate::big_picture::components::fx::track_hover(body, hover_key);
    // primary: `on_open` (the lightbox with the local slot); press.y: remove
    let open = on_open.unwrap_or_else(|| Handler::new(|_, _| {}));
    let actions = hydra_bp_nav::item_actions::FocusItemActions {
        primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(open.clone()),
        press: hydra_bp_nav::item_actions::FocusItemPressActions {
            x: None,
            y: Some(remove),
        },
        ..Default::default()
    };
    FocusItem::new(focus_id)
        .navigation_overrides(overrides)
        .actions(actions)
        .on_click(open)
        .wrap(body)
        .into_any_element()
}

/// The local screenshot actions: the pending deletion, the busy ids and
/// the confirmation's motion.
#[derive(Default)]
struct LocalDelete {
    /// The screenshot asked about and where the focus goes after it.
    pending: Option<(String, Option<String>)>,
    busy: std::collections::HashSet<String>,
    motion: crate::big_picture::components::modal::ModalMotion,
}

thread_local! {
    static LOCAL_DELETE: std::cell::RefCell<LocalDelete> =
        std::cell::RefCell::new(LocalDelete::default());
}

fn redraw(cx: &mut gpui::App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Asks to delete a local screenshot, the focus going to `focus_after`
/// after it.
fn request_local_delete(s: &LocalScreenshot, focus_after: Option<String>, cx: &mut gpui::App) {
    LOCAL_DELETE.with(|d| {
        let mut d = d.borrow_mut();
        d.pending = Some((s.client_id.clone(), focus_after));
        d.motion.set_visible(true, std::time::Instant::now());
    });
    redraw(cx);
}

fn close_local_delete(cx: &mut gpui::App) {
    LOCAL_DELETE.with(|d| {
        d.borrow_mut()
            .motion
            .set_visible(false, std::time::Instant::now())
    });
    redraw(cx);
}

/// Deletes the local screenshot through the main app's service, the focus
/// to the neighbour, the toast.
fn confirm_local_delete(cx: &mut gpui::App) {
    let Some((client_id, focus_after)) = LOCAL_DELETE.with(|d| d.borrow().pending.clone()) else {
        return;
    };
    LOCAL_DELETE.with(|d| d.borrow_mut().busy.insert(client_id.clone()));
    redraw(cx);
    crate::ui_thread::spawn(
        "bp-delete-local-screenshot",
        {
            let client_id = client_id.clone();
            move || crate::screenshots::delete_local_screenshot(&client_id)
        },
        move |_, cx| {
            LOCAL_DELETE.with(|d| {
                let mut d = d.borrow_mut();
                d.busy.remove(&client_id);
                d.motion.set_visible(false, std::time::Instant::now());
            });
            if let Some(id) = focus_after
                && let Some(window) = cx.active_window()
            {
                let _ = window.update(cx, |_, window, _| {
                    crate::big_picture::nav::set_focus(&id, window);
                });
            }
            crate::big_picture::components::toast::show_success(
                tr("big_picture.screenshots_deleted").to_string(),
                Default::default(),
                cx,
            );
            redraw(cx);
        },
    );
}

/// The local delete's confirmation modal (the game page draws it after
/// the lightbox; None: it is in the modal layer).
pub fn render_local_delete(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = std::time::Instant::now();
    let (mounted, loading) = LOCAL_DELETE.with(|d| {
        let d = d.borrow();
        let loading = d
            .pending
            .as_ref()
            .is_some_and(|(id, _)| d.busy.contains(id));
        (d.motion.mounted(now), loading)
    });
    if !mounted {
        return None;
    }
    let motion = LOCAL_DELETE.with(|d| std::mem::take(&mut d.borrow_mut().motion));
    let modal = ConfirmationModal {
        layer_id: "local-screenshot-delete-confirmation".into(),
        title: exact(&tr("big_picture.screenshots_review_delete_title")),
        description: exact(&tr("screenshots.delete_local_screenshot_description")),
        confirm_label: exact(&tr("big_picture.screenshots_review_delete")),
        cancel_label: exact(&tr("big_picture.screenshots_cancel")),
        on_close: Handler::new(|_, cx| close_local_delete(cx)),
        on_confirm: Handler::new(|_, cx| confirm_local_delete(cx)),
        loading,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    LOCAL_DELETE.with(|d| d.borrow_mut().motion = motion);
    if let Some(modal) = modal {
        crate::big_picture::components::modal::layer_portal(modal);
    }
    None
}

/// The user's uploads of the game, first page: on a worker.
pub fn fetch_mine(shop: &str, object_id: &str) -> Option<Result<Page, ()>> {
    fetch_mine_page(shop, object_id, None)
}

/// A page of the user's uploads of the game (the one after `cursor`), on
/// a worker.
pub fn fetch_mine_page(
    shop: &str,
    object_id: &str,
    cursor: Option<&str>,
) -> Option<Result<Page, ()>> {
    let user = crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string))?;
    if shop == "custom" {
        return None;
    }
    let (path, query) = hydra_core::screenshots::feed::user_screenshots_path(
        &user,
        cursor,
        COUNT,
        "recent",
        Some(shop),
        Some(object_id),
    );
    let api = crate::app::api();
    let query: Vec<(&str, String)> = query.iter().map(|(k, v)| (*k, v.clone())).collect();
    Some(
        api.get(&path, &query, Options::default())
            .map(|v| Page::from_value(&v))
            .map_err(|_| ()),
    )
}

/// The community's top four: on a worker.
pub fn fetch_community(shop: &str, object_id: &str) -> Page {
    let signed_in = crate::app::user_details().is_some();
    let (path, query) =
        hydra_core::screenshots::feed::game_screenshots_path(shop, object_id, None, COUNT, "top");
    let api = crate::app::api();
    let query: Vec<(&str, String)> = query.iter().map(|(k, v)| (*k, v.clone())).collect();
    api.get(
        &path,
        &query,
        if signed_in {
            Options::default()
        } else {
            Options::public()
        },
    )
    .map(|v| Page::from_value(&v))
    .unwrap_or_default()
}

/// How long the box waits for the uploads once the local list is read.
const PUBLISHED_WAIT_MS: f32 = 1500.;

/// The user hides community screenshots.
pub fn community_hidden() -> bool {
    crate::app::preferences()
        .get("hideCommunityScreenshots")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// My Screenshots, at navigation order 0.5 in the sidebar.
pub fn render(
    state: &MyScreenshots,
    community_shop: &str,
    left: FocusOverrideTarget,
    on_view_all: Handler,
    on_retry: Handler,
    window: &mut Window,
) -> Option<AnyElement> {
    if !crate::screenshot_ui::enabled() {
        return None;
    }
    let mine_items: &[Screenshot] = match &state.mine {
        Some(Ok(page)) => &page.items,
        _ => &[],
    };
    // the pending local ones merged with the uploads, and the box's status
    // (the local read can't fail here); without a signed-in user (or a
    // custom game) the published side is off
    let published_enabled = crate::app::user_details().is_some() && community_shop != "custom";
    let local_items: &[LocalScreenshot] = state.local.as_deref().unwrap_or(&[]);
    let status = hydra_core::screenshots::mine::status(
        state.local.is_some(),
        false,
        published_enabled,
        state.mine.is_some(),
        matches!(state.mine, Some(Err(()))),
    );
    use hydra_core::screenshots::mine::Status;
    let mine_loaded = status != Status::Loading;
    let mine_failed = status == Status::Failed;
    let partial = status == Status::Partial;
    let all = merged(local_items, mine_items);
    let items: Vec<Entry> = all.iter().take(COUNT).copied().collect();
    let has_community = community_shop != "custom";
    let falls_back = has_community
        && !community_hidden()
        && mine_loaded
        && !mine_failed
        && !partial
        && items.is_empty();
    let community: Vec<Entry> = state
        .community
        .as_ref()
        .map(|p| p.items.iter().take(COUNT).map(Entry::Uploaded).collect())
        .unwrap_or_default();
    let show_community = falls_back && !community.is_empty();
    let title = if falls_back {
        tr("screenshots.community_screenshots_tab")
    } else {
        tr("screenshots.my_screenshots")
    };
    // settled: the uploads answered, or 1.5s passed with the local ones
    // read (the grid shows the local tiles without waiting longer)
    let waited = || {
        state.since.is_some_and(|since| {
            let ms = since.elapsed().as_secs_f32() * 1000.;
            if ms < PUBLISHED_WAIT_MS {
                window.request_animation_frame();
            }
            ms >= PUBLISHED_WAIT_MS
        })
    };
    let settled = mine_loaded || (state.local.is_some() && waited());
    let show_grid = settled && !items.is_empty() && !mine_failed;
    let show_message = !show_grid && !show_community && !partial;
    let message_loading = !settled || (falls_back && state.community.is_none());
    let view_all = show_community || show_grid || (has_community && mine_loaded && !falls_back);

    Some(Group::vertical(REGION_ID).navigation_order(0.5).scope(|| {
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(3.)))
            .mt(px(1.))
            .p(px(16.))
            .rounded_b(px(12.))
            .bg(theme::secondary());
        if show_grid {
            // the lightbox's entries, on the uploads feed's paging
            let entries = viewer_entries(state);
            let focus_after = viewer_focus_after(&items, &entries, &left);
            let viewer = ViewerSlot {
                entries,
                focus_after,
                paging: Some(screenshots::lightbox::Paging {
                    source: MINE_PAGING,
                    has_more: published_enabled
                        && matches!(&state.mine, Some(Ok(p)) if p.next_cursor.is_some()),
                    failed: state.more_failed,
                    load_more: |cx| super::load_more_my_screenshots(cx),
                }),
            };
            body = body.child(grid(&items, false, left.clone(), Some(&viewer), window));
        }
        if show_community {
            body = body.child(grid(&community, true, left.clone(), None, window));
        }
        if show_message {
            body = body.child(message(message_loading));
        }
        if partial {
            body = body.child(partial_notice(left.clone(), on_retry.clone(), window));
        }
        if view_all {
            body = body.child(
                Button::new(VIEW_ALL_ID, tr("big_picture.screenshots_view_all"))
                    .variant(Variant::Secondary)
                    .size(Size::Small)
                    .icon("squares-four", 18.)
                    .full_width()
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Left, left.clone())
                            .with(FocusDirection::Right, FocusOverrideTarget::Block),
                    )
                    // the screenshots modal
                    .on_click(on_view_all.clone())
                    .render(window),
            );
        }
        div()
            .relative()
            .flex()
            .flex_col()
            .child(nav::elements::region_probe(REGION_ID))
            .child(
                // the title: 16px, line height 1, 0.01em
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(16.))
                    .rounded_t(px(12.))
                    .bg(theme::secondary())
                    .child(
                        super::super::library::hero::tight_line(16., 16.)
                            .text_color(theme::text_secondary())
                            .letter_spacing(px(0.16))
                            .whitespace_nowrap()
                            .child(title),
                    ),
            )
            .child(body)
            .into_any_element()
    }))
}

/// The box's message: loading, or the empty copy with the hotkey hint.
fn message(loading: bool) -> AnyElement {
    let mut el = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme::spacing(2.)))
        .py(px(theme::spacing(2.)))
        .text_color(theme::text_secondary())
        .text_center()
        .child(icon("image", 20., theme::text_secondary()))
        .child(
            div()
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .child(tr(if loading {
                    "big_picture.screenshots_loading"
                } else {
                    "big_picture.screenshots_empty_filtered"
                })),
        );
    if !loading {
        // the hotkey hint: grayscale
        let prefs = crate::app::preferences();
        let hotkey = hydra_core::screenshots::preferences::format_hotkey(
            &hydra_core::screenshots::preferences::normalize_hotkey(prefs.get("screenshotHotkey")),
        );
        el = el.child(
            div()
                .grayscale_text()
                .w_full()
                .text_center()
                // the message's 14px wins over the hint's 12px; line height 1.4
                // and opacity 0.85 stay
                .text_size(px(14.))
                .line_height(px(19.6))
                .opacity(0.85)
                .child(crate::app::tr_with(
                    "big_picture.screenshots_empty_own_hint",
                    &[("hotkey", hotkey.into())],
                )),
        );
    }
    el.into_any_element()
}

/// The partial notice: one side failed to load (here only the uploads
/// can), its message and Retry.
fn partial_notice(left: FocusOverrideTarget, on_retry: Handler, window: &mut Window) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme::spacing(2.)))
        .text_color(theme::text_secondary())
        .text_size(px(13.))
        .line_height(theme::normal_line_height(13.))
        .text_center()
        .child(tr("screenshots.published_screenshots_load_failed"))
        .child(
            Button::new(RETRY_ID, tr("big_picture.screenshots_retry"))
                .variant(Variant::Secondary)
                .size(Size::Small)
                .icon("arrow-clockwise", 18.)
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(FocusDirection::Left, left)
                        .with(FocusDirection::Right, FocusOverrideTarget::Block),
                )
                .on_click(on_retry)
                .render(window),
        )
        .into_any_element()
}

/// The focus id of an entry: an upload's id, `local:<clientId>`, or
/// `community:<id>` in the fallback.
fn entry_id(entry: &Entry, community: bool) -> String {
    match entry {
        Entry::Local(s) => item_id(&format!("local:{}", s.client_id)),
        Entry::Uploaded(s) if community => item_id(&format!("community:{}", s.id)),
        Entry::Uploaded(s) => item_id(&s.id),
    }
}

/// The lightbox's local slot: the viewer's entries and the focus after a
/// local delete, by client id.
pub struct ViewerSlot {
    pub entries: Vec<screenshots::lightbox::Entry>,
    pub focus_after: std::collections::HashMap<String, Option<String>>,
    /// The uploads feed's paging (more to load, the loader, a failed page).
    pub paging: Option<screenshots::lightbox::Paging>,
}

impl ViewerSlot {
    /// Opens the lightbox on the entries, at `entry_id`.
    pub fn open(&self, entry_id: &str) -> Handler {
        let entries = self.entries.clone();
        let focus_after = self.focus_after.clone();
        let at = entries
            .iter()
            .position(|e| match e {
                screenshots::lightbox::Entry::Local(l) => {
                    format!("local:{}", l.client_id) == entry_id
                }
                screenshots::lightbox::Entry::Uploaded(s) => s.id == entry_id,
            })
            .unwrap_or(0);
        let paging = self.paging;
        Handler::new(move |_, cx| {
            screenshots::lightbox::open_entries_paged(
                entries.clone(),
                at,
                focus_after.clone(),
                paging,
                cx,
            )
        })
    }
}

/// The focus after deleting each local entry in the viewer: the next shown
/// item, else the previous; one not shown goes to the last shown item;
/// else the left target.
fn viewer_focus_after(
    shown: &[Entry],
    entries: &[screenshots::lightbox::Entry],
    left: &FocusOverrideTarget,
) -> std::collections::HashMap<String, Option<String>> {
    let left_id = match left {
        FocusOverrideTarget::Item { item_id } => Some(item_id.clone()),
        _ => None,
    };
    entries
        .iter()
        .filter_map(|e| match e {
            screenshots::lightbox::Entry::Local(l) => Some(l),
            screenshots::lightbox::Entry::Uploaded(_) => None,
        })
        .map(|l| {
            let index = shown
                .iter()
                .position(|e| matches!(e, Entry::Local(x) if x.client_id == l.client_id));
            let target = match index {
                Some(i) => shown
                    .get(i + 1)
                    .or(i.checked_sub(1).and_then(|p| shown.get(p)))
                    .map(|e| entry_id(e, false))
                    .or(left_id.clone()),
                None => shown.last().map(|e| entry_id(e, false)).or(left_id.clone()),
            };
            (l.client_id.clone(), target)
        })
        .collect()
}

/// The grid: two columns, a full-width thumbnail when there are one or
/// two, and the third of three.
fn grid(
    items: &[Entry],
    community: bool,
    left: FocusOverrideTarget,
    viewer: Option<&ViewerSlot>,
    window: &mut Window,
) -> AnyElement {
    let count = items.len();
    let full = |index: usize| count <= 2 || (count == 3 && index == 2);
    // the body's content box: 500 - 2 x 16
    let width = 500. - 32.;
    let half = (width - theme::spacing(3.)) / 2.;
    Group::grid(GRID_REGION_ID).navigation_order(0.).scope(|| {
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut index = 0;
        while index < count {
            if full(index) {
                rows.push(thumbnail(
                    items,
                    community,
                    index,
                    width,
                    left.clone(),
                    viewer,
                    window,
                ));
                index += 1;
            } else {
                let mut row = div().flex().gap(px(theme::spacing(3.)));
                row = row.child(thumbnail(
                    items,
                    community,
                    index,
                    half,
                    left.clone(),
                    viewer,
                    window,
                ));
                if index + 1 < count {
                    row = row.child(thumbnail(
                        items,
                        community,
                        index + 1,
                        half,
                        left.clone(),
                        viewer,
                        window,
                    ));
                }
                rows.push(row.into_any_element());
                index += 2;
            }
        }
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(3.)))
            .child(nav::elements::region_probe(GRID_REGION_ID))
            .children(rows)
            .into_any_element()
    })
}

/// An upload's thumbnail, or a local tile (thumbnail look).
fn thumbnail(
    items: &[Entry],
    community: bool,
    index: usize,
    width: f32,
    left: FocusOverrideTarget,
    viewer: Option<&ViewerSlot>,
    window: &mut Window,
) -> AnyElement {
    let count = items.len();
    let id = entry_id(&items[index], community);
    let left_id = match &left {
        FocusOverrideTarget::Item { item_id } => Some(item_id.clone()),
        _ => None,
    };
    // the thumbnail's navigation
    let overrides = if count <= 2 || (count == 3 && index == 2) {
        FocusOverrides::new()
            .with(FocusDirection::Left, left)
            .with(FocusDirection::Right, FocusOverrideTarget::Block)
    } else if index % 2 == 0 {
        FocusOverrides::new().with(FocusDirection::Left, left)
    } else {
        FocusOverrides::new()
            .with(
                FocusDirection::Left,
                FocusOverrideTarget::item(entry_id(&items[index - 1], community)),
            )
            .with(FocusDirection::Right, FocusOverrideTarget::Block)
    };
    let s = match items[index] {
        Entry::Uploaded(s) => s,
        Entry::Local(local) => {
            // the focus after a delete: the next item, else the previous, else
            // the left target
            let focus_after = items
                .get(index + 1)
                .or(index.checked_sub(1).and_then(|i| items.get(i)))
                .map(|e| entry_id(e, community))
                .or(left_id);
            // opens the lightbox at the local entry
            let open = viewer.map(|v| v.open(&format!("local:{}", local.client_id)));
            return local_tile(
                local,
                id,
                width,
                TileVariant::Thumbnail,
                overrides,
                focus_after,
                open,
                window,
            );
        }
    };
    let height = width * 9. / 16.;
    let (picture, failed) = screenshots::picture(s, width, height, 1., 10., window);
    // the placeholder
    let placeholder = failed.then(|| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon("image", 24., theme::text_secondary()))
    });
    let blurred = screenshots::blur_reason(s);
    let chip = |name: &'static str, count: i64| {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(22.))
            .px(px(theme::SPACING_UNIT))
            .border_1()
            .border_color(white(0.15))
            .rounded(px(6.))
            .bg(black(0.4))
            .backdrop_blur(px(8.))
            .shadow(vec![css_shadow(0., 2., 4., black(0.2))])
            .text_color(white(0.95))
            .text_size(px(12.))
            .line_height(theme::normal_line_height(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon(name, 12., white(0.95)))
            .child(count.to_string())
    };
    let mut stats = div()
        .absolute()
        .top(px(theme::SPACING_UNIT))
        .right(px(theme::SPACING_UNIT))
        .flex()
        .gap(px(theme::SPACING_UNIT))
        .grayscale_text()
        .child(chip(
            if s.liked_by_me {
                "heart-fill"
            } else {
                "heart-bold"
            },
            s.like_count,
        ));
    if crate::screenshot_ui::comments_enabled() {
        stats = stats.child(chip("chat-circle-bold", s.comment_count));
    }
    let label = blurred.map(|reason| {
        let (glyph, text) = match reason {
            screenshots::BlurReason::Sensitive => (
                "warning-circle-bold",
                tr("big_picture.screenshots_sensitive"),
            ),
            screenshots::BlurReason::Spoiler => {
                ("eye-slash-bold", tr("big_picture.screenshots_spoiler"))
            }
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(theme::SPACING_UNIT))
            .text_color(theme::text())
            .text_size(px(13.))
            .line_height(theme::normal_line_height(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon(glyph, 16., theme::text()))
            .child(text)
    });
    let lit = nav::is_focused(&id);
    let hover_key = format!("{id}-hover");
    let hovered = nav::pointer_events() && crate::big_picture::components::fx::hovered(&hover_key);
    let body = div()
        .id(SharedString::from(id.clone()))
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(10.))
                .overflow_hidden()
                .bg(black(1.))
                .children(picture)
                .children(placeholder)
                .child(stats)
                .children(label),
        )
        // hovered / focused: 2px white, 3px out
        .when(lit || hovered, |d| d.child(outline(2., 3., 10., white(1.))));
    let body = crate::big_picture::components::fx::track_hover(body, hover_key);
    // opens the lightbox (the community fallback: its own lightbox on the
    // shown items)
    let open = {
        let inner = match viewer {
            Some(v) => v.open(&s.id),
            None => {
                let list: Vec<Screenshot> = items
                    .iter()
                    .filter_map(|e| match e {
                        Entry::Uploaded(s) => Some((*s).clone()),
                        Entry::Local(_) => None,
                    })
                    .collect();
                let at = list.iter().position(|x| x.id == s.id).unwrap_or(0);
                Handler::new(move |_, cx| screenshots::lightbox::open(list.clone(), at, cx))
            }
        };
        // the sensitive gate first
        screenshots::sensitive_modal::guarded(s, inner)
    };
    FocusItem::new(id)
        .navigation_overrides(overrides)
        .primary(open.clone())
        .on_click(open)
        .wrap(body)
        .into_any_element()
}
