//! The game options' Danger Zone "My screenshots" section: the title and
//! three danger buttons (delete all / published / local), each disabled
//! while deleting or when there's nothing to delete, a confirmation, then
//! the deletion on a worker (hydra-core `screenshots::my_game`) and its
//! toast.
//!
//! The counts load when the section shows, again when the local
//! screenshots change (the published one only when this game's uploaded
//! copies changed), and after a deletion. Under `HYDRA_SCREENSHOTS_MOCK`
//! the API calls are the mock's and the local side is the mock's list.

use std::cell::RefCell;
use std::sync::Arc;

use gpui::{
    AnyElement, App, IntoElement, ParentElement, SharedString, Styled, WeakEntity, div, px,
};
use hydra_core::api::{HydraApi, Options};
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::my_game::{self as logic, Bridge, Deletion, Target};
use serde_json::Value;

use super::GamePage;
use crate::app::{self, tr};
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex, white};

#[derive(Default)]
struct State {
    /// The game the section shows for (None: not on screen).
    mounted: Option<(String, String)>,
    page: Option<WeakEntity<GamePage>>,
    local: usize,
    published: usize,
    local_request: u64,
    published_request: u64,
    /// `published_copies_key`'s last value (None: no change seen yet)
    copies_key: Option<String>,
    deleting: bool,
    listening: bool,
    /// Big Picture's danger zone shows the section: its repaint.
    notify: Option<fn(&mut App)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn t(key: &str) -> SharedString {
    tr(&format!("screenshots.{key}"))
}

fn redraw(cx: &mut App) {
    if let Some(page) = with(|s| s.page.clone()) {
        let _ = page.update(cx, |_, cx| cx.notify());
    }
    if let Some(notify) = with(|s| s.notify) {
        notify(cx);
    }
}

/// Big Picture's danger zone: the same
/// counts for the game shown there, repainted through `notify`.
pub(crate) fn mount_for(shop: &str, object_id: &str, notify: fn(&mut App)) {
    with(|s| s.notify = Some(notify));
    mount_game(shop, object_id);
}

/// The counts and whether a deletion runs: (local, published, deleting).
pub(crate) fn counts() -> (usize, usize, bool) {
    with(|s| (s.local, s.published, s.deleting))
}

/// The deletion for Big Picture's confirmation: the same worker, the
/// counts and the lists refreshed; `done` shows its own toasts.
pub(crate) fn run_for(
    deletion: Deletion,
    done: impl FnOnce(&logic::DeletionResult, &mut App) + Send + 'static,
    cx: &mut App,
) {
    run_with(deletion, Some(Box::new(done)), cx);
}

/// The API and the local screenshots for `screenshots::my_game` (on a
/// worker).
struct AppBridge {
    api: Arc<HydraApi>,
    mock: bool,
}

impl Bridge for AppBridge {
    fn api_get(&self, path: &str, query: &[(&'static str, String)]) -> Result<Value, String> {
        self.api
            .get(path, query, Options::default())
            .map_err(|e| e.to_string())
    }

    fn api_delete(&self, path: &str) -> Result<Value, String> {
        self.api
            .delete(path, Options::default())
            .map_err(|e| e.to_string())
    }

    fn local_screenshots_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<Vec<LocalScreenshot>, String> {
        Ok(if self.mock {
            crate::screenshot_ui::mock_local::for_game(shop, object_id)
        } else {
            crate::screenshots::local_screenshots_for_game(shop, object_id)
        })
    }

    fn delete_local_screenshots_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<usize, String> {
        Ok(if self.mock {
            crate::screenshot_ui::mock_local::delete_files_for_game(shop, object_id)
        } else {
            crate::screenshots::delete_local_screenshots_for_game(shop, object_id)
        })
    }

    fn count_local_screenshot_files(&self, shop: &str, object_id: &str) -> Result<usize, String> {
        Ok(if self.mock {
            crate::screenshot_ui::mock_local::count_files_for_game(shop, object_id)
        } else {
            crate::screenshots::count_local_screenshot_files_for_game(shop, object_id)
        })
    }

    fn published_screenshot_ids_for_game(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<Vec<String>, String> {
        Ok(if self.mock {
            Vec::new()
        } else {
            crate::screenshots::published_screenshot_ids_for_game(shop, object_id)
        })
    }

    fn forget_published_screenshots(&self, ids: &[String]) -> Result<usize, String> {
        Ok(if self.mock {
            ids.len()
        } else {
            crate::screenshots::forget_published_screenshots(ids)
        })
    }
}

fn bridge() -> AppBridge {
    AppBridge {
        api: app::api(),
        mock: crate::screenshot_ui::mock_enabled(),
    }
}

/// Counts the local screenshots again.
fn refresh_local() {
    let Some((shop, object_id)) = with(|s| s.mounted.clone()) else {
        return;
    };
    let request = with(|s| {
        s.local_request += 1;
        s.local_request
    });
    let bridge = bridge();
    crate::ui_thread::spawn(
        "my-screenshots-local-count",
        move || bridge.count_local_screenshot_files(&shop, &object_id),
        move |result, cx| {
            if with(|s| s.local_request) != request {
                return;
            }
            match result {
                Ok(count) => with(|s| s.local = count),
                Err(error) => {
                    log::error!(target: "renderer", "Failed to count screenshots for the game: {error}")
                }
            }
            redraw(cx);
        },
    );
}

/// Counts the published screenshots again (a failure counts 0).
fn refresh_published() {
    let Some((shop, object_id)) = with(|s| s.mounted.clone()) else {
        return;
    };
    let request = with(|s| {
        s.published_request += 1;
        s.published_request
    });
    let bridge = bridge();
    let user_id = crate::screenshot_ui::viewer_id();
    crate::ui_thread::spawn(
        "my-screenshots-published-count",
        move || logic::count_published(&shop, &object_id, user_id.as_deref(), &bridge),
        move |result, cx| {
            if with(|s| s.published_request) != request {
                return;
            }
            let count = result.unwrap_or_else(|error| {
                log::error!(target: "renderer", "Failed to count screenshots for the game: {error}");
                0
            });
            with(|s| s.published = count);
            redraw(cx);
        },
    );
}

fn refresh_counts() {
    refresh_local();
    refresh_published();
}

/// The local screenshots changed: the local count, and the published one
/// when this game's uploaded copies changed.
fn on_local_change(list: &[LocalScreenshot]) {
    let Some((shop, object_id)) = with(|s| s.mounted.clone()) else {
        return;
    };
    let key = logic::published_copies_key(list, &shop, &object_id);
    let changed = with(|s| {
        let changed = s.copies_key.as_deref() != Some(key.as_str());
        s.copies_key = Some(key);
        changed
    });
    refresh_local();
    if changed {
        refresh_published();
    }
}

/// The section left the screen (another category, the modal closed): its
/// reads are dropped, and it loads again next time.
pub(super) fn unmount() {
    with(|s| {
        if s.mounted.take().is_some() {
            s.local_request += 1;
            s.published_request += 1;
            s.copies_key = None;
            s.local = 0;
            s.published = 0;
        }
    });
}

fn mount(shop: &str, object_id: &str, page: WeakEntity<GamePage>) {
    with(|s| s.page = Some(page));
    mount_game(shop, object_id);
}

fn mount_game(shop: &str, object_id: &str) {
    let key = (shop.to_string(), object_id.to_string());
    let fresh = with(|s| {
        if s.mounted.as_ref() == Some(&key) {
            return false;
        }
        s.mounted = Some(key);
        s.copies_key = None;
        s.local = 0;
        s.published = 0;
        true
    });
    if !fresh {
        return;
    }
    if !with(|s| std::mem::replace(&mut s.listening, true)) {
        crate::screenshots::on_local_screenshots_change(|list, _| on_local_change(list));
    }
    refresh_counts();
}

/// The confirmation, then the deletion.
fn request(deletion: Deletion, cx: &mut App) {
    let label = deletion.label_key();
    let confirm = Confirm::new(
        t(&format!("{label}_title")),
        t(&format!("{label}_description")),
        t("delete"),
        t("cancel"),
        true,
        move |_, cx| run(deletion, cx),
    );
    modal::confirm(confirm, cx);
}

/// The confirmation's action: the deletion, the counts and the screenshot
/// lists refreshed, and the toast.
fn run(deletion: Deletion, cx: &mut App) {
    run_with(deletion, None, cx);
}

type DeletionDone = Box<dyn FnOnce(&logic::DeletionResult, &mut App) + Send>;

fn run_with(deletion: Deletion, done: Option<DeletionDone>, cx: &mut App) {
    let Some((shop, object_id)) = with(|s| s.mounted.clone()) else {
        return;
    };
    with(|s| s.deleting = true);
    redraw(cx);
    let target = Target {
        shop,
        object_id,
        is_signed_in: crate::screenshot_ui::viewer_id().is_some(),
    };
    let bridge = bridge();
    let mock = bridge.mock;
    crate::ui_thread::spawn(
        "my-screenshots-delete",
        move || logic::delete_my_game_screenshots(deletion, &target, &bridge),
        move |result, cx| {
            with(|s| s.deleting = false);
            if mock {
                crate::screenshot_ui::mock_local::broadcast_now(cx);
            }
            // these counts and the Mine lists refresh
            refresh_counts();
            crate::screenshot_ui::notify_my_game_screenshots_changed(cx);
            if let Some(done) = done {
                done(&result, cx);
                redraw(cx);
                return;
            }
            if result.ok {
                toast::success(
                    app::tr_count(
                        "screenshots.screenshots_deleted_count",
                        result.deleted as f64,
                        &[],
                    ),
                    cx,
                );
            } else {
                log::error!(
                    target: "renderer",
                    "Failed to delete screenshots for the game: {:?}",
                    result.error
                );
                toast::error(
                    t(logic::error_key(
                        deletion,
                        result.error_code,
                        result.deleted,
                    )),
                    cx,
                );
            }
            redraw(cx);
        },
    );
}

/// The section: border-top, 16px margin and padding above, the title
/// (1.17em bold) and the danger buttons' row (wrap, 8px).
pub(super) fn section(shop: &str, object_id: &str, page: WeakEntity<GamePage>) -> AnyElement {
    mount(shop, object_id, page);
    let (local, published, deleting) = with(|s| (s.local, s.published, s.deleting));
    let buttons = Deletion::ALL.map(|deletion| {
        let id = match deletion {
            Deletion::All => "my-screenshots-delete-all",
            Deletion::Published => "my-screenshots-delete-published",
            Deletion::Local => "my-screenshots-delete-local",
        };
        button(id, ButtonTheme::Danger)
            .label(t(deletion.label_key()))
            .disabled(deleting || !logic::has_something_to_delete(deletion, local, published))
            .on_click(move |_, _, cx| request(deletion, cx))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .mt(px(16.))
        .pt(px(16.))
        .border_t_1()
        .border_color(white(0.08))
        .child(
            div()
                .text_size(px(theme::BODY_SIZE * 1.17))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(hex(theme::BODY))
                .child(t("my_screenshots")),
        )
        .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
        .into_any_element()
}
